//! The icons drawn in `docs/design/ui/icons` (by its `build.py`), put into
//! the program as `app/` does, and picked by the same registry rules
//! (`app/src/look.rs`: `file_icon`, `folder_icon`).

use std::collections::HashMap;
use std::sync::OnceLock;

use nsh_core::element::{Image, ImageSrc};
use nsh_core::prelude::*;
use rust_embed::RustEmbed;
use serde_json::Value;

/// Antigravity's and Posit Assistant's marks stay out of the app until
/// their owners allow it (Juanjose, 2026-11-18).
#[derive(RustEmbed)]
#[folder = "../docs/design/ui/icons/"]
#[include = "*/*.svg"]
#[include = "registry.json"]
#[exclude = "vendor/**"]
#[exclude = "agents/antigravity.svg"]
#[exclude = "agents/posit.svg"]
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

/// A one-colour system icon (`chevron.right`, `close`...), drawn in `color`.
pub fn icon(name: &str, size: f32, color: AdaptiveColor) -> Image {
    let src = source(&format!("system/{name}.svg")).unwrap_or_else(|| ImageSrc::from(""));
    image(src).size(px(size)).flex_none().tint_color(color)
}

/// An agent’s mark, using the generic artwork for paused agents whose
/// logos are omitted from the app.
pub fn agent(kind: &str, size: f32, ink: AdaptiveColor) -> Image {
    match kind {
        "codex" | "openscience" => {
            let path = format!("agents/{kind}.svg");
            let src = source(&path).unwrap_or_else(|| ImageSrc::from(""));
            image(src).size(px(size)).flex_none().tint_color(ink)
        }
        "claude" | "omp" | "pi" => picture(&format!("agents/{kind}"), size),
        _ => picture("agents/generic", size),
    }
}

/// A coloured icon (`bio/fastq`, `folders/data`): its light version in the
/// light appearance when it has one.
pub fn picture(path: &str, size: f32) -> Image {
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
    .size(px(size))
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
}
