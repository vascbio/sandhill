//! Calls that answer pings, read blobs, save project settings, and report system state and the log.

use super::*;

static SYSTEM_NAME: std::sync::LazyLock<String> =
    std::sync::LazyLock::new(|| match std::env::consts::OS {
        "linux" => std::fs::read_to_string("/etc/os-release")
            .ok()
            .as_deref()
            .and_then(linux_pretty_name)
            .unwrap_or_else(|| "Linux".into()),
        "macos" => std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
            .ok()
            .as_deref()
            .and_then(macos_product_version)
            .map_or_else(|| "macOS".into(), |version| format!("macOS {version}")),
        other => other.into(),
    });

fn linux_pretty_name(release: &str) -> Option<String> {
    // Later assignments win, as when reading the file in a shell.
    let value = release
        .lines()
        .rev()
        .find_map(|line| line.trim().strip_prefix("PRETTY_NAME="))?;
    let (value, escaped) = if let Some(value) = value.strip_prefix('"') {
        (value.strip_suffix('"')?, true)
    } else if let Some(value) = value.strip_prefix('\'') {
        (value.strip_suffix('\'')?, false)
    } else {
        (value, true)
    };
    if value.is_empty() {
        return None;
    }
    if !escaped || !value.contains('\\') {
        return Some(value.to_owned());
    }
    let mut name = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '\\' && matches!(chars.peek(), Some('\\' | '"' | '\'' | '$' | '`')) {
            name.extend(chars.next());
        } else {
            name.push(ch);
        }
    }
    Some(name)
}

fn macos_product_version(plist: &str) -> Option<String> {
    let options = roxmltree::ParsingOptions {
        allow_dtd: true,
        ..Default::default()
    };
    let doc = roxmltree::Document::parse_with_options(plist, options).ok()?;
    let dict = doc
        .root_element()
        .children()
        .find(|node| node.has_tag_name("dict"))?;
    let mut entries = dict.children().filter(|node| node.is_element());
    while let (Some(key), Some(value)) = (entries.next(), entries.next()) {
        if key.has_tag_name("key") && key.text() == Some("ProductVersion") {
            if !value.has_tag_name("string") {
                return None;
            }
            let version = value.text()?.trim();
            return (!version.is_empty()).then(|| version.to_owned());
        }
    }
    None
}

impl Daemon {
    pub(super) fn ping(&self) -> Result<Value> {
        Ok(serde_json::to_value(PingReply {
            protocol_version: PROTOCOL_VERSION,
            daemon_version: env!("CARGO_PKG_VERSION").to_string(),
            home: std::env::var("HOME").unwrap_or_default(),
            hostname: hostname(),
            os: std::env::consts::OS.into(),
            os_name: SYSTEM_NAME.as_str().into(),
            build: crate::build_id().to_string(),
            user: self.user.clone(),
            started_ms: self.started_ms,
            started_by: self.options.started_by.clone(),
            lifecycle: if self.stopping.load(Ordering::Acquire) {
                "stopping"
            } else if self.maintenance.load(Ordering::Acquire) {
                "stopped"
            } else {
                "ready"
            }
            .into(),
        })?)
    }

    pub(super) fn get_blob(&self, hash: String, near: Option<String>) -> Result<Value> {
        let mut bytes = self.journal.blobs().get(&hash);
        if bytes.is_err()
            && let Some(path) = near
                .and_then(|n| files::resolve(&n).ok())
                .and_then(|doc| sidecar::blob_path(&doc, &hash))
        {
            bytes = std::fs::read(path);
        }
        let bytes = bytes.with_context(|| format!("no blob {hash}"))?;
        Ok(serde_json::to_value(Blob {
            hash,
            data: String::from_utf8_lossy(&bytes).into_owned(),
        })?)
    }

    pub(super) async fn save_project_settings(
        &self,
        path: String,
        settings: sandhill_proto::ProjectSettings,
    ) -> Result<Value> {
        let root = PathBuf::from(projects::normalize(&path)?);
        if !root.is_dir() {
            anyhow::bail!("{} is not a folder", root.display());
        }
        let machine = settings.chat_history == ChatHistory::Machine;
        let own = self.own_folder();
        let setup = blocking({
            let root = root.clone();
            move || {
                projects::settings::write(&root, &settings)?;
                Ok(projects::setup_scoped(&root, own))
            }
        })
        .await?;
        if machine {
            chats::move_out(&self.terminals, &root)?;
        }
        Ok(serde_json::to_value(setup)?)
    }

    pub(super) async fn system_stats(&self, path: Option<String>) -> Result<Value> {
        let journal = self.journal.clone();
        let jobs: Vec<(String, u32)> = self
            .terminals
            .list()
            .into_iter()
            .filter(|t| t.kind == TERMINAL_JOB && t.running)
            .filter_map(|t| Some((t.id.clone(), self.terminals.pid(&t.id)?)))
            .collect();
        Ok(serde_json::to_value(
            blocking(move || {
                let path = match path {
                    Some(path) => files::resolve(&path)?,
                    None => PathBuf::from(std::env::var_os("HOME").unwrap_or("/".into())),
                };
                let kernels: Vec<(String, u32)> = journal
                    .sessions()?
                    .into_iter()
                    .filter(|s| s.status != SessionStatus::Ended)
                    .filter_map(|s| Some((s.id, s.pid?)))
                    .collect();
                Ok(crate::system::stats(&path, &kernels, &jobs))
            })
            .await?,
        )?)
    }

    pub(super) async fn read_log(&self, bytes: Option<u64>) -> Result<Value> {
        let path = self.state.log_path();
        let tail = blocking(move || crate::logfile::tail(&path, bytes.unwrap_or(LOG_TAIL)))
            .await
            .map_err(|err| match self.options.started_by.as_str() {
                // Then the service manager keeps the log.
                "launchd" | "systemd" => anyhow!(
                    "{err:#}; sandhilld runs under {}, which keeps its log",
                    self.options.started_by
                ),
                _ => err,
            })?;
        Ok(serde_json::to_value(tail)?)
    }
}

#[cfg(test)]
mod tests {
    use super::{linux_pretty_name, macos_product_version};

    #[test]
    fn linux_uses_the_pretty_name() {
        assert_eq!(
            linux_pretty_name("NAME=Ubuntu\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n")
                .as_deref(),
            Some("Ubuntu 24.04.1 LTS")
        );
        assert_eq!(
            linux_pretty_name(r#"PRETTY_NAME="Linux \"Example\"""#).as_deref(),
            Some("Linux \"Example\"")
        );
        assert_eq!(
            linux_pretty_name("PRETTY_NAME=Alpine").as_deref(),
            Some("Alpine")
        );
        assert_eq!(linux_pretty_name("PRETTY_NAME=''\nNAME=Linux"), None);
    }

    #[test]
    fn macos_uses_the_product_version() {
        let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0"><dict>
    <key>ProductBuildVersion</key><string>25B78</string>
    <key>ProductVersion</key>
    <string>26.1</string>
</dict></plist>"#;
        assert_eq!(macos_product_version(text).as_deref(), Some("26.1"));
        assert_eq!(
            macos_product_version(
                "<plist><dict><key>ProductVersion</key><integer>26</integer></dict></plist>"
            ),
            None
        );
    }
}
