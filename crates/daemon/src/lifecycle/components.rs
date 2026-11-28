use super::*;
use sandhill_proto::{
    ARK_PATH, BIN_PATH, DAEMON_PATH, INSTALL_PATH, OLD_DAEMON_PATH, RUFF_PATH, TY_PATH,
};

use crate::paths::legacy_path;

pub(super) fn component_paths() -> [(&'static str, &'static str); 6] {
    [
        ("sandhilld", DAEMON_PATH),
        ("ark", ARK_PATH),
        ("ty", TY_PATH),
        ("ruff", RUFF_PATH),
        ("systemd", ".config/systemd/user/sandhilld.service"),
        (
            "launchd",
            "Library/LaunchAgents/dev.sandhill.sandhilld.plist",
        ),
    ]
}
pub(super) fn legacy_components() -> impl Iterator<Item = (&'static str, String)> {
    std::iter::once(("sandhilld", OLD_DAEMON_PATH.into())).chain(
        ["ark", "ty", "ruff"]
            .into_iter()
            .map(|name| (name, format!("{}/{name}", legacy_path(BIN_PATH)))),
    )
}

/// Find the record for this exact path, whether its folder has moved or not.
pub(super) fn component_manifest(home: &Path, id: &str, relative: &str) -> Option<PathBuf> {
    let name = format!("{id}.json");
    [INSTALL_PATH, legacy_path(INSTALL_PATH)]
        .into_iter()
        .map(|dir| home.join(dir).join(&name))
        .find(|path| {
            read_safe(path)
                .ok()
                .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
                .is_some_and(|value| value["path"] == relative)
        })
}

pub(super) fn owned_component(
    home: &Path,
    id: &str,
    relative: &str,
    manifest: &Path,
) -> Result<String> {
    let bytes = read_safe(manifest).context("No readable ownership record.")?;
    let record: Value = serde_json::from_slice(&bytes)?;
    if record["version"] != 1 || record["component"] != id || record["path"] != relative {
        bail!("The ownership record doesn't match this path.");
    }
    let path = home.join(relative);
    let parent = SafeDir::open(path.parent().context("No installed file parent.")?)?;
    let mut file = parent.open_file(path.file_name().context("No installed file name.")?)?;
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 64 * 1024];
    loop {
        let bytes = file.read(&mut buffer)?;
        if bytes == 0 {
            break;
        }
        hasher.update(&buffer[..bytes]);
    }
    let digest = sandhill_proto::hex(&hasher.finalize());
    if record["sha256"] != digest {
        bail!("The installed file has changed.");
    }
    Ok(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ownership_requires_manifest_and_matching_contents() {
        let temp = tempfile::tempdir().unwrap();
        let home = temp.path().canonicalize().unwrap();
        let relative = DAEMON_PATH;
        let path = home.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, b"owned").unwrap();
        let manifest = home.join("manifest.json");
        assert!(owned_component(&home, "sandhilld", relative, &manifest).is_err());
        assert!(path.exists());
        std::fs::write(&manifest, serde_json::to_vec(&json!({"version":1,"component":"sandhilld","path":relative,"sha256":sandhill_proto::hex(&Sha256::digest(b"owned"))})).unwrap()).unwrap();
        std::fs::write(&path, b"modified").unwrap();
        assert!(owned_component(&home, "sandhilld", relative, &manifest).is_err());
        assert!(path.exists());
        std::fs::write(&path, b"owned").unwrap();
        assert_eq!(
            owned_component(&home, "sandhilld", relative, &manifest).unwrap(),
            sandhill_proto::hex(&Sha256::digest(b"owned")),
        );
    }
}
