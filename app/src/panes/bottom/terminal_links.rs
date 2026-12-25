use nsh_core::prelude::*;
use sandhill_proto::{Call, FileStat};
use sandhill_terminal::Link;

use crate::workbench::Workbench;

pub(super) fn open(wb: &Workbench, initial: &str, link: &Link) {
    if ["http://", "https://"]
        .iter()
        .any(|scheme| link.target.starts_with(scheme))
    {
        drop(open_url(link.target.clone()));
        return;
    }
    let (Some(project), Some(daemon)) = (wb.project_path(), wb.daemon()) else {
        return;
    };
    let cwd = link
        .cwd
        .as_deref()
        .and_then(local_path)
        .unwrap_or_else(|| initial.to_string());
    let Some(path) = local_path(&link.target) else {
        return;
    };
    let (path, line, column) = split_position(&path);
    let Some(rel) = project_file(path, &cwd, &project) else {
        return;
    };
    let Some(path) = wb.join(&rel) else {
        return;
    };
    let wb = wb.clone();
    let stat = daemon.call::<Vec<FileStat>>(Call::StatFiles {
        paths: vec![path],
        pixels: false,
    });
    wb.clone().task(async move {
        if stat
            .await
            .is_ok_and(|stats| stats.first().is_some_and(|file| file.mtime_ms.is_some()))
            && wb.project_path().as_ref() == Some(&project)
        {
            if let Some(line) = line {
                wb.side
                    .editor_link
                    .set(Some((rel.clone(), line, column.unwrap_or(1))));
            }
            wb.open_file(rel);
        }
    });
}

fn local_path(target: &str) -> Option<String> {
    let Some(uri) = target.strip_prefix("file://") else {
        return (!target.contains("://")).then(|| target.to_string());
    };
    let path = if uri.starts_with('/') {
        uri
    } else {
        uri.strip_prefix("localhost")?
    };
    if !path.starts_with('/') {
        return None;
    }
    sandhill_daemon::url::decode_legacy_strict(path).filter(|path| !path.contains('\0'))
}

fn split_position(path: &str) -> (&str, Option<u32>, Option<u32>) {
    let Some((before, last)) = path.rsplit_once(':') else {
        return (path, None, None);
    };
    let Ok(last) = last.parse::<u32>() else {
        return (path, None, None);
    };
    if let Some((name, line)) = before.rsplit_once(':')
        && let Ok(line) = line.parse::<u32>()
    {
        return (name, Some(line), Some(last));
    }
    (before, Some(last), None)
}

/// Lexical POSIX resolution, as the GPUI terminal does. The daemon checks
/// whether the file exists on its device before the workbench opens it.
fn project_file(path: &str, cwd: &str, project: &str) -> Option<String> {
    use std::path::{Component, Path, PathBuf};
    fn normalize(path: &Path) -> PathBuf {
        let mut absolute = PathBuf::from("/");
        for part in path.components() {
            match part {
                Component::Normal(name) => absolute.push(name),
                Component::ParentDir => {
                    absolute.pop();
                }
                _ => {}
            }
        }
        absolute
    }
    if path.starts_with("~/") {
        return None;
    }
    let full = normalize(&Path::new(cwd).join(path));
    let relative = full.strip_prefix(normalize(Path::new(project))).ok()?;
    let rel = relative.to_str()?;
    (!rel.is_empty()).then(|| rel.to_string())
}

#[cfg(test)]
mod tests {
    #[test]
    fn percent_encoding_terminal_file_links() {
        use super::local_path;
        assert_eq!(
            local_path("file://localhost/é+%2b%C3%A4%+A").as_deref(),
            Some("/é++ä\n")
        );
        assert_eq!(local_path("./é+%ZZ").as_deref(), Some("./é+%ZZ"));
        for bad in ["%", "%2", "%ZZ", "%aé", "%FF", "%00"] {
            assert_eq!(local_path(&format!("file:///{bad}")), None, "{bad}");
        }
    }

    #[test]
    fn project_links_handle_positions_and_reject_neighbouring_folders() {
        use super::*;
        assert_eq!(split_position("file.R:12:4"), ("file.R", Some(12), Some(4)));
        assert_eq!(
            project_file("../notes.R", "/tmp/project/run", "/tmp/project").as_deref(),
            Some("notes.R")
        );
        assert_eq!(
            project_file("/tmp/projects/file.R", "/tmp/project", "/tmp/project"),
            None
        );
        assert_eq!(
            local_path("file:///tmp/a%20b.R").as_deref(),
            Some("/tmp/a b.R")
        );
        assert_eq!(local_path("file://elsewhere/file.R"), None);
    }
}
