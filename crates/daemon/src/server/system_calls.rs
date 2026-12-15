//! Calls that answer pings, read blobs, save project settings, and report system state and the log.

use super::*;

/// The system's kind (Rust's, `linux` or `macos`) and its readable name,
/// as the ping reports them. A Linux device's name is its distribution and
/// version from `/etc/os-release` ("Ubuntu 24.04.1 LTS"), empty when the
/// file has none: the app then shows nothing beside the device's name
/// (Juanjose, 2026-12-15).
static SYSTEM: std::sync::LazyLock<(String, String)> = std::sync::LazyLock::new(|| {
    if let Some(file) = test_os_release() {
        let release = std::fs::read_to_string(file).ok();
        return (
            "linux".into(),
            linux_release_name(release.as_deref()).unwrap_or_default(),
        );
    }
    let name = match std::env::consts::OS {
        "linux" => {
            let release = std::fs::read_to_string("/etc/os-release").ok();
            linux_release_name(release.as_deref()).unwrap_or_default()
        }
        "macos" => std::fs::read_to_string("/System/Library/CoreServices/SystemVersion.plist")
            .ok()
            .as_deref()
            .and_then(macos_product_version)
            .map_or_else(|| "macOS".into(), |version| format!("macOS {version}")),
        other => other.into(),
    };
    (std::env::consts::OS.into(), name)
});

/// Internal test override: a made-up `/etc/os-release` for a test daemon,
/// which then reports Linux with that file's name, so a Linux device's
/// label can be checked from a Mac. Read in every build, as the other
/// `SANDHILL_TEST_` overrides are: the app's screen tests run against a
/// release daemon in CI.
fn test_os_release() -> Option<std::path::PathBuf> {
    std::env::var_os("SANDHILL_TEST_OS_RELEASE").map(Into::into)
}

/// A Linux system's readable name from its os-release `release`:
/// `PRETTY_NAME`, else `NAME` and `VERSION_ID`; none without the file or
/// either.
fn linux_release_name(release: Option<&str>) -> Option<String> {
    let release = release?;
    if let Some(pretty) = os_release_value(release, "PRETTY_NAME") {
        return Some(pretty);
    }
    let name = os_release_value(release, "NAME")?;
    let version = os_release_value(release, "VERSION_ID")?;
    Some(format!("{name} {version}"))
}

/// The value of `key` in an os-release file, unquoted; none when it is
/// missing or empty.
fn os_release_value(release: &str, key: &str) -> Option<String> {
    // Later assignments win, as when reading the file in a shell.
    let value = release.lines().rev().find_map(|line| {
        line.trim()
            .strip_prefix(key)
            .and_then(|rest| rest.strip_prefix('='))
    })?;
    let (value, escaped) = if let Some(value) = value.strip_prefix('"') {
        (value.strip_suffix('"')?, true)
    } else if let Some(value) = value.strip_prefix('\'') {
        (value.strip_suffix('\'')?, false)
    } else {
        (value, true)
    };
    let value = value.trim();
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
            os: SYSTEM.0.clone(),
            os_name: SYSTEM.1.clone(),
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
    use super::{linux_release_name, macos_product_version};

    fn name(release: &str) -> Option<String> {
        linux_release_name(Some(release))
    }

    #[test]
    fn linux_uses_the_pretty_name() {
        assert_eq!(
            name("NAME=Ubuntu\nPRETTY_NAME=\"Ubuntu 24.04.1 LTS\"\nID=ubuntu\n").as_deref(),
            Some("Ubuntu 24.04.1 LTS")
        );
        assert_eq!(
            name(r#"PRETTY_NAME="Linux \"Example\"""#).as_deref(),
            Some("Linux \"Example\"")
        );
        assert_eq!(name("PRETTY_NAME=Alpine").as_deref(), Some("Alpine"));
        assert_eq!(name("PRETTY_NAME=''\nNAME=Linux"), None);
    }

    /// The files of Ubuntu 24.04, Debian 12 and Rocky Linux 9 as they
    /// ship, a file with only `NAME` and `VERSION_ID`, and none: nothing
    /// is shown beside the device's name then (Juanjose, 2026-12-15).
    #[test]
    fn linux_names_ubuntu_debian_and_rocky_and_nothing_without_the_file() {
        let ubuntu = r#"PRETTY_NAME="Ubuntu 24.04.1 LTS"
NAME="Ubuntu"
VERSION_ID="24.04"
VERSION="24.04.1 LTS (Noble Numbat)"
VERSION_CODENAME=noble
ID=ubuntu
ID_LIKE=debian
HOME_URL="https://www.ubuntu.com/"
UBUNTU_CODENAME=noble
"#;
        assert_eq!(name(ubuntu).as_deref(), Some("Ubuntu 24.04.1 LTS"));
        let debian = r#"PRETTY_NAME="Debian GNU/Linux 12 (bookworm)"
NAME="Debian GNU/Linux"
VERSION_ID="12"
VERSION="12 (bookworm)"
VERSION_CODENAME=bookworm
ID=debian
"#;
        assert_eq!(
            name(debian).as_deref(),
            Some("Debian GNU/Linux 12 (bookworm)")
        );
        let rocky = r#"NAME="Rocky Linux"
VERSION="9.4 (Blue Onyx)"
ID="rocky"
ID_LIKE="rhel centos fedora"
VERSION_ID="9.4"
PLATFORM_ID="platform:el9"
PRETTY_NAME="Rocky Linux 9.4 (Blue Onyx)"
ANSI_COLOR="0;32"
"#;
        assert_eq!(name(rocky).as_deref(), Some("Rocky Linux 9.4 (Blue Onyx)"));
        // Without PRETTY_NAME: NAME and VERSION_ID; NAME alone isn't
        // enough, nor a key that only starts the same.
        assert_eq!(
            name("NAME=\"Ubuntu\"\nVERSION_ID=\"24.04\"\n").as_deref(),
            Some("Ubuntu 24.04")
        );
        assert_eq!(name("NAME=\"Ubuntu\"\n"), None);
        assert_eq!(name("PRETTY_NAME_EXTRA=x\nNAMES=y\n"), None);
        assert_eq!(linux_release_name(None), None);
        assert_eq!(name(""), None);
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
