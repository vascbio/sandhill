//! Read-only command metadata for the message box, without starting a turn.

pub(crate) mod folders;
mod probes;

use std::path::Path;

use serde_json::{Value, json};

/// Include enabled skills installed through Sandhill even if agent discovery fails.
pub async fn list(kind: &str, cwd: &str, root: &Path) -> Vec<Value> {
    let mut commands = match kind {
        "claude" | "antigravity" => {
            let kind = kind.to_string();
            let cwd = cwd.to_string();
            let home = std::env::var_os("HOME").map(std::path::PathBuf::from);
            tokio::task::spawn_blocking(move || {
                folders::list(&kind, Path::new(&cwd), home.as_deref())
            })
            .await
            .unwrap_or_default()
        }
        "codex" | "pi" => probes::list(kind, Path::new(cwd)).await.unwrap_or_default(),
        _ => Vec::new(),
    };
    if let Ok(skills) = crate::skills::enabled(root) {
        commands.extend(skills.into_iter().map(|skill| {
            json!({"kind": "guide", "name": skill.name, "description": skill.description,
                "prompt": format!("For this message, follow the skill “{}”: read it first with the get_skill tool.", skill.name)})
        }));
    }
    commands
}

pub(crate) fn item(kind: &str, name: &str, description: &str) -> Value {
    json!({"kind": kind, "name": name.trim().trim_start_matches('/'),
        "description": description.split_whitespace().collect::<Vec<_>>().join(" ")})
}
