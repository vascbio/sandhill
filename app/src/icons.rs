//! The icons drawn in `docs/design/ui/icons` (by its `build.py`), put into
//! the program as `app/` does, and picked by the same registry rules
//! (`app/src/look.rs`: `file_icon`, `folder_icon`).

use std::collections::HashMap;
use std::sync::OnceLock;

use nsh_core::element::{Image, ImageSrc, Svg, svg};
use nsh_core::prelude::*;
use rust_embed::RustEmbed;
use serde_json::Value;

#[derive(RustEmbed)]
#[folder = "../docs/design/ui/icons/"]
#[include = "*/*.svg"]
#[include = "registry.json"]
#[exclude = "vendor/**"]
struct Icons;

fn markup(file: &str) -> Option<String> {
    Icons::get(file).map(|f| String::from_utf8_lossy(&f.data).into_owned())
}

/// The source of an embedded SVG, made once.
fn source(file: &str) -> Option<ImageSrc> {
    static CACHE: OnceLock<std::sync::Mutex<HashMap<String, Option<String>>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().ok()?;
    let text = cache
        .entry(file.to_string())
        .or_insert_with(|| markup(file))
        .clone()?;
    Some(ImageSrc::svg_markup(&text))
}

/// An icon's size: one of `look.rs`'s roles (`look::icon`,
/// `look::icon_small`, `look::icon_large`...), which follow General's
/// Interface size, or a closure for one of the few fixed sizes
/// (`|| 24.0`).
pub trait IconSize: Copy + 'static {
    fn points(self) -> f32;
}

impl<F: Fn() -> f32 + Copy + 'static> IconSize for F {
    fn points(self) -> f32 {
        self()
    }
}

/// Whether control icon `name` is a filled shape (no line to set):
/// `registry.json` says how each is painted.
fn filled(name: &str) -> bool {
    static FILLED: OnceLock<Vec<String>> = OnceLock::new();
    FILLED
        .get_or_init(|| {
            let registry: Value = Icons::get("registry.json")
                .and_then(|f| serde_json::from_slice(&f.data).ok())
                .unwrap_or_default();
            registry["icons"]
                .as_object()
                .map(|icons| {
                    icons
                        .iter()
                        .filter(|(_, v)| v["paint"] == "fill")
                        .map(|(k, _)| k.clone())
                        .collect()
                })
                .unwrap_or_default()
        })
        .iter()
        .any(|f| f == name)
}

/// The width of a control icon's line in its drawing's own units, so it
/// is `line` points at `size` points: the drawings are Lucide's 24-unit
/// grid fitted into 16 units (`build.py`), shown at `size`.
pub fn line_units(line: f32, size: f32) -> f32 {
    line * 24.0 / size.max(1.0)
}

/// Control icon `name`'s markup with its line written for `size` points
/// (`look::icon_line`), one source per icon, size and line, made once.
/// Filled icons are left as drawn. `build.py` gives every stroked icon one
/// `stroke-width="2"`, on its group.
fn lined(name: &str, size: f32) -> ImageSrc {
    type Key = (String, u32, u32);
    static CACHE: OnceLock<std::sync::Mutex<HashMap<Key, ImageSrc>>> = OnceLock::new();
    let line = crate::look::icon_line(size);
    let key = (
        name.to_string(),
        (size * 100.0).round() as u32,
        (line * 100.0).round() as u32,
    );
    let Ok(mut cache) = CACHE.get_or_init(Default::default).lock() else {
        return ImageSrc::svg_markup(EMPTY);
    };
    cache
        .entry(key)
        .or_insert_with(|| {
            ImageSrc::svg_markup(&lined_markup(name, size, line).unwrap_or_else(|| EMPTY.into()))
        })
        .clone()
}

/// Control icon `name`'s markup with a `line`-point line at `size` points.
fn lined_markup(name: &str, size: f32, line: f32) -> Option<String> {
    let text = markup(&format!("system/{name}.svg"))?;
    if filled(name) {
        return Some(text);
    }
    let width = line_units(line, size);
    Some(text.replacen(
        "stroke-width=\"2\"",
        &format!("stroke-width=\"{width:.4}\""),
        1,
    ))
}

/// What an icon that isn't there draws: nothing.
const EMPTY: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 16 16"/>"#;

/// A control icon (`chevron.right`, `close`...), drawn as a vector at the
/// screen's own pixels with one line at every size (`look::icon_line`),
/// in `color`: its `currentColor` is its text colour, so a button changes
/// it under the pointer (`group_hover(|s| s.text_color(…))`).
pub fn icon(name: &str, size: impl IconSize, color: AdaptiveColor) -> Svg {
    glyph(name, size).text_color(color)
}

/// [`icon`] in the text colour of the view around it, so a button's state
/// colours it (`look::icon_button`, `look::close_button`).
pub fn glyph(name: &str, size: impl IconSize) -> Svg {
    let name = name.to_string();
    glyph_of(move || name.clone(), size)
}

/// [`glyph`] whose icon can change (a fold chevron pointing down while open).
pub fn glyph_of(name: impl Fn() -> String + 'static, size: impl IconSize) -> Svg {
    svg(move || lined(&name(), size.points()))
        .size(move || px(size.points()))
        .flex_none()
}

/// The agent's mark, or a generic mark for saved conversations.
pub fn agent(kind: &str, size: impl IconSize, ink: AdaptiveColor) -> Image {
    match kind {
        "codex" => {
            let path = format!("agents/{kind}.svg");
            let src = source(&path).unwrap_or_else(|| ImageSrc::from(""));
            image(src)
                .size(move || px(size.points()))
                .flex_none()
                .tint_color(ink)
        }
        "claude" => picture("agents/claude", size),
        _ => picture("agents/generic", size),
    }
}

/// A coloured icon (`bio/fastq`, `folders/data`): its light version in the
/// light appearance when it has one.
pub fn picture(path: &str, size: impl IconSize) -> Image {
    let light = source(&format!("{path}.light.svg"));
    let dark = source(&format!("{path}.svg")).unwrap_or_else(|| ImageSrc::from(""));
    let light = light.unwrap_or_else(|| dark.clone());
    image(move || {
        if dark_now() {
            dark.clone()
        } else {
            light.clone()
        }
    })
    .size(move || px(size.points()))
    .flex_none()
}

fn dark_now() -> bool {
    nsh_core::element::dark()
}

struct Resolve {
    compressed: Vec<String>,
    names: HashMap<String, String>,
    prefixes: HashMap<String, String>,
    extensions: HashMap<String, String>,
    fallback: String,
    folders: HashMap<String, String>,
    folder_extensions: HashMap<String, String>,
    folder_fallback: String,
}

fn resolve() -> &'static Resolve {
    static RESOLVE: OnceLock<Resolve> = OnceLock::new();
    RESOLVE.get_or_init(|| {
        let registry: Value = Icons::get("registry.json")
            .and_then(|f| serde_json::from_slice(&f.data).ok())
            .unwrap_or_default();
        let r = &registry["resolve"];
        let map = |v: &Value| -> HashMap<String, String> {
            v.as_object()
                .map(|o| {
                    o.iter()
                        .filter_map(|(k, v)| Some((k.clone(), v.as_str()?.to_string())))
                        .collect()
                })
                .unwrap_or_default()
        };
        Resolve {
            compressed: r["compressed"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|v| v.as_str().map(str::to_string))
                        .collect()
                })
                .unwrap_or_default(),
            names: map(&r["names"]),
            prefixes: map(&r["prefixes"]),
            extensions: map(&r["extensions"]),
            fallback: r["fallback"].as_str().unwrap_or("file").to_string(),
            folders: map(&r["folders"]),
            folder_extensions: map(&r["folderExtensions"]),
            folder_fallback: r["folderFallback"].as_str().unwrap_or("other").to_string(),
        }
    })
}

/// The icon for a file (`bio/…`), by its name.
pub fn file_icon(path: &str) -> String {
    let r = resolve();
    let name = path.rsplit('/').next().unwrap_or(path).to_lowercase();
    if let Some(icon) = r.names.get(&name) {
        return format!("bio/{icon}");
    }
    if let Some((_, icon)) = r
        .prefixes
        .iter()
        .find(|(p, _)| name.starts_with(p.as_str()))
    {
        return format!("bio/{icon}");
    }
    let mut parts: Vec<&str> = name.split('.').skip(1).collect();
    // sample.fastq.gz is a FASTQ file.
    if parts.len() > 1
        && parts
            .last()
            .is_some_and(|e| r.compressed.iter().any(|c| c == e))
    {
        parts.pop();
    }
    let icon = parts
        .last()
        .and_then(|ext| r.extensions.get(*ext))
        .unwrap_or(&r.fallback);
    format!("bio/{icon}")
}

/// The icon for a folder, by its name (`folders/…`); a folder that is one
/// data set, such as a Zarr store, has its format's file icon.
pub fn folder_icon(name: &str) -> String {
    let r = resolve();
    let name = name.to_lowercase();
    if let Some(icon) = name
        .rsplit_once('.')
        .and_then(|(_, ext)| r.folder_extensions.get(ext))
    {
        return format!("bio/{icon}");
    }
    let icon = r.folders.get(&name).unwrap_or(&r.folder_fallback);
    format!("folders/{icon}")
}

/// The built-in folder and file icons a project can use instead of its
/// folder icon (`folders/…`, then `bio/…`), by path without `.svg`
/// (`app/src/look.rs`'s `project_icon_choices`).
pub fn project_icon_choices() -> Vec<String> {
    let mut folders = Vec::new();
    let mut files = Vec::new();
    for path in Icons::iter() {
        // `*.light.svg` are the light theme's versions of the same icons.
        let Some(name) = path
            .strip_suffix(".svg")
            .filter(|name| !name.ends_with(".light"))
        else {
            continue;
        };
        if name.starts_with("folders/") {
            folders.push(name.to_string());
        } else if name.starts_with("bio/") {
            files.push(name.to_string());
        }
    }
    folders.sort();
    files.sort();
    folders.extend(files);
    folders
}

#[cfg(test)]
mod tests {
    #[test]
    fn files_and_folders_get_todays_icons() {
        assert_eq!(super::file_icon("a/analysis.ipynb"), "bio/notebook");
        assert_eq!(super::file_icon("reads.fastq.gz"), "bio/fastq");
        assert_eq!(super::file_icon("plot.R"), "bio/r");
        assert!(super::markup("system/chevron.right.svg").is_some());
    }

    /// The shell's language mark is Sandhill's own prompt, in the code
    /// family's blue in each theme, not Bash's logo (Juanjose, 2026-11-26).
    #[test]
    fn the_shell_mark_is_sandhills_own_prompt() {
        let dark = super::markup("lang/shell.svg").unwrap();
        let light = super::markup("lang/shell.light.svg").unwrap();
        for (svg, blue) in [(&dark, "#81cffc"), (&light, "#06658e")] {
            assert!(svg.contains("a prompt, >_"), "{svg}");
            assert!(svg.contains(blue), "{svg}");
        }
        let registry: serde_json::Value =
            serde_json::from_str(&super::markup("registry.json").unwrap()).unwrap();
        let source = &registry["icons"]["lang.shell"]["source"];
        assert_eq!(source["library"], "sandhill", "{source}");
        assert_eq!(source["path"], "icons/shell-prompt.svg", "{source}");
        assert_eq!(
            crate::panes::kernels::language_icon("bash"),
            Some("lang/shell")
        );
    }

    /// The running mark (Juanjose, 2026-12-18: "绿色的空心圆…只不过是空心的，另外用
    /// 虚线画圆") is the circle of a done or failed step, hollow and drawn
    /// as six dashes, Sandhill's own drawing, with the same line as theirs at
    /// every size; nothing in it is filled (it was half filled from
    /// 2026-12-13, Q1292).
    #[test]
    fn the_running_mark_is_a_steps_circle_hollow_and_dashed() {
        let running = super::markup("system/step.running.svg").unwrap();
        let done = super::markup("system/step.done.svg").unwrap();
        assert!(
            done.contains("<circle cx=\"12\" cy=\"12\" r=\"10\""),
            "{done}"
        );
        // Six arcs of the done mark's circle (radius 10 about 12, 12), with
        // gaps between them.
        assert!(!running.contains("<circle"), "{running}");
        let arcs = running.matches("A10 10 0 0 1 ").count();
        assert_eq!(arcs, 6, "{running}");
        assert_eq!(running.matches('M').count(), 6, "{running}");
        assert!(
            !running.contains("currentColor\" stroke=\"none\""),
            "{running}"
        );
        assert!(running.contains("fill=\"none\""), "{running}");
        let registry: serde_json::Value =
            serde_json::from_str(&super::markup("registry.json").unwrap()).unwrap();
        let icon = &registry["icons"]["step.running"];
        assert_eq!(icon["paint"], "stroke", "{icon}");
        assert_eq!(icon["source"]["library"], "sandhill", "{icon}");
        for (size, line) in [(12.0, 1.0), (9.0, 1.0), (14.0, 1.5), (7.0, 1.0)] {
            let width = |name: &str| {
                let svg = super::lined_markup(name, size, line).unwrap();
                let at = svg.find("stroke-width=\"").unwrap() + 14;
                svg[at..at + 6].to_string()
            };
            assert_eq!(width("step.running"), width("step.done"), "{size}");
        }
    }

    /// Every control icon is drawn with one line, the same at every size:
    /// 1 point at the default 14 is 24/14 of Lucide's units, 1.5 points at
    /// 18 is 2; filled shapes keep their markup.
    #[test]
    fn control_icons_take_one_line_at_every_size() {
        let close = super::lined_markup("close", 14.0, 1.0).unwrap();
        assert!(close.contains("stroke-width=\"1.7143\""), "{close}");
        let chevron = super::lined_markup("chevron.right", 12.0, 1.0).unwrap();
        assert!(chevron.contains("stroke-width=\"2.0000\""), "{chevron}");
        let large = super::lined_markup("search", 20.0, 1.5).unwrap();
        assert!(large.contains("stroke-width=\"1.8000\""), "{large}");
        let linux = super::lined_markup("device.linux", 14.0, 1.0).unwrap();
        assert_eq!(linux, super::markup("system/device.linux.svg").unwrap());
        // Each stroked icon has the one width `build.py` promises.
        let registry: serde_json::Value =
            serde_json::from_slice(&super::Icons::get("registry.json").unwrap().data).unwrap();
        for (name, icon) in registry["icons"].as_object().unwrap() {
            if icon["kind"] != "system" || icon["paint"] != "stroke" {
                continue;
            }
            let svg = super::markup(&format!("system/{name}.svg")).unwrap();
            assert_eq!(svg.matches("stroke-width=").count(), 1, "{name}");
            assert!(svg.contains("stroke-width=\"2\""), "{name}");
        }
    }
}
