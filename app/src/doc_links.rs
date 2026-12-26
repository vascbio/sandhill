//! Where a document's links lead, and going there: in rendered Markdown and
//! a notebook's text cells by a click (`md_links`), on a Quarto page by
//! ⌘-click or F12 (`quarto_page::links`). A link to a website opens in the
//! Mac's browser, an e-mail address in its mail program, and a file of the
//! project as a click on it in Files opens it, which for a web page is the
//! Viewer; its path counts from the document's folder. The click is the
//! user's own, so they work in Restricted Mode too
//! (`docs/decisions/files.md`).

use nsh_core::prelude::*;
use sandhill_proto::{Call, FileStat};

use crate::md_images::{Refused, project_path};
use crate::workbench::Workbench;

/// Where a link leads.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Leads {
    /// To a place of the document itself, by its id.
    Place(String),
    /// Out of Sandhill, to a website or an e-mail address.
    Outside,
    /// To a file of the project, by its path in it.
    File(String),
    /// To nothing that Sandhill opens, and what to say of it.
    Refused(String),
    /// To another kind of address, such as another app's own: a click does
    /// nothing.
    Nowhere,
}

/// Where the link to `url` leads in the document shown.
pub(crate) fn leads(wb: &Workbench, url: &str) -> Leads {
    let document = (wb.notebook).with_untracked(|nb| nb.as_ref().map(|nb| nb.path.clone()));
    let project = wb.project_path().unwrap_or_default();
    read(url, &document.unwrap_or_default(), &project)
}

/// Goes where the link to `url` leads: `place` goes to one of the document.
pub(crate) fn follow(wb: &Workbench, url: &str, place: impl FnOnce(&str)) {
    match leads(wb, url) {
        Leads::Place(id) => place(&id),
        Leads::Outside => drop(open_url(url.to_owned())),
        Leads::File(rel) => open(wb, rel),
        Leads::Refused(why) => wb.notice.problem(why),
        Leads::Nowhere => {}
    }
}

/// Opens the project's file `rel` in a tab, if it is there: the daemon of
/// the project's computer is asked.
fn open(wb: &Workbench, rel: String) {
    let (Some(daemon), Some(path)) = (wb.daemon(), wb.join(&rel)) else {
        return;
    };
    let project = wb.project_path();
    let stat = daemon.call::<Vec<FileStat>>(Call::StatFiles {
        paths: vec![path],
        pixels: false,
    });
    let wb = wb.clone();
    wb.clone().task(async move {
        let stat = stat.await;
        if wb.project_path() != project {
            return;
        }
        let why = match stat.as_deref() {
            Ok([file, ..]) if file.directory_revision.is_some() => format!("{rel} is a folder."),
            Ok([file, ..]) if file.mtime_ms.is_some() => return wb.open_file(rel),
            Ok(_) => format!("No such file in this project: {rel}"),
            Err(err) => format!("Could not open {rel}: {err:#}"),
        };
        wb.notice.problem(why);
    });
}

/// Where the link to `url` leads in `document`, a file of `project`: both
/// are paths on the project's computer.
fn read(url: &str, document: &str, project: &str) -> Leads {
    let place = |id: &str| {
        let id = percent_encoding::percent_decode_str(id);
        Leads::Place(id.decode_utf8_lossy().into_owned())
    };
    if let Some(id) = url.strip_prefix('#') {
        return place(id);
    }
    if opens_outside(url) {
        return Leads::Outside;
    }
    if url.is_empty() || url.starts_with("//") || has_scheme(url) {
        return Leads::Nowhere;
    }
    let folder = document.rsplit_once('/').map_or("", |(folder, _)| folder);
    // Any other colon is one of the file's name.
    let path = match project_path(&url.replace(':', "%3A"), folder, project) {
        Ok(path) => path,
        Err(Refused::Path) => return Leads::Refused(format!("Not a file's address: {url}")),
        Err(Refused::Address | Refused::Outside) => {
            return Leads::Refused(format!("Outside this project, so not opened: {url}"));
        }
    };
    match url.split_once('#') {
        Some((_, id)) if path == document => place(id),
        _ => {
            let rel = path.strip_prefix(project.trim_end_matches('/'));
            Leads::File(rel.unwrap_or(&path).trim_start_matches('/').to_string())
        }
    }
}

/// Whether the link to `url` opens outside Sandhill: a website in the Mac's
/// browser, or an e-mail address in its mail program, as in Help. Nothing
/// else does, such as another app's own kind of address.
pub(crate) fn opens_outside(url: &str) -> bool {
    let url = url.to_ascii_lowercase();
    let mut kinds = ["http://", "https://", "mailto:"].iter();
    kinds.any(|kind| url.starts_with(kind))
}

/// Whether `url` starts with what kind of address it is (`vscode:`), as a
/// file's path doesn't.
fn has_scheme(url: &str) -> bool {
    let of_one = |c: char| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.');
    url.split_once(':').is_some_and(|(kind, _)| {
        kind.starts_with(|c: char| c.is_ascii_alphabetic()) && kind.chars().all(of_one)
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const PROJECT: &str = "/data/airway";
    const DOCUMENT: &str = "/data/airway/docs/notes.md";

    fn file(rel: &str) -> Leads {
        Leads::File(rel.into())
    }

    #[test]
    fn a_link_leads_to_a_place_a_website_or_a_file_of_the_project() {
        let place = |id: &str| Leads::Place(id.into());
        let outside =
            |url: &str| Leads::Refused(format!("Outside this project, so not opened: {url}"));
        for (url, expected) in [
            ("#qc-results", place("qc-results")),
            ("#%E5%B7%AE", place("差")),
            ("notes.md#qc", place("qc")),
            ("../docs/notes.md#qc", place("qc")),
            (
                "https://www.ncbi.nlm.nih.gov/gene/7157#summary",
                Leads::Outside,
            ),
            ("http://example.org", Leads::Outside),
            ("HTTPS://Example.org/a?b=c", Leads::Outside),
            ("mailto:someone@example.org", Leads::Outside),
            // From the document's folder.
            ("methods.md", file("docs/methods.md")),
            ("./methods.md#cells", file("docs/methods.md")),
            ("../results/de.csv", file("results/de.csv")),
            ("my%20methods.md", file("docs/my methods.md")),
            ("my methods.md", file("docs/my methods.md")),
            ("notes.md", file("docs/notes.md")),
            ("/data/airway/report.qmd#qc", file("report.qmd")),
            ("https/methods.md", file("docs/https/methods.md")),
            ("runs/10:30.log", file("docs/runs/10:30.log")),
            ("../../other/de.csv", outside("../../other/de.csv")),
            ("/data/airway2/de.csv", outside("/data/airway2/de.csv")),
            ("/etc/hosts", outside("/etc/hosts")),
            ("~/de.csv", outside("~/de.csv")),
            ("..", outside("..")),
            (
                "50%.csv",
                Leads::Refused("Not a file's address: 50%.csv".into()),
            ),
            ("file:///bin/ls", Leads::Nowhere),
            ("file:///data/airway/report.qmd", Leads::Nowhere),
            ("javascript:alert(1)", Leads::Nowhere),
            ("vscode://file/bin/ls", Leads::Nowhere),
            ("ftp://example.org/genes.gtf", Leads::Nowhere),
            ("//example.org", Leads::Nowhere),
            ("https:", Leads::Nowhere),
            ("", Leads::Nowhere),
        ] {
            assert_eq!(read(url, DOCUMENT, PROJECT), expected, "{url}");
        }
    }

    proptest! {
        /// However a path is written, the file that opens is in the project.
        #[test]
        fn no_link_opens_a_file_outside_the_project(
            url in "(/data/airway|/|~)?(\\.\\.?|a|%2[eEfF]|%5[cC]|[/#?:é ]){0,12}",
        ) {
            if let Leads::File(rel) = read(&url, DOCUMENT, PROJECT) {
                prop_assert!(!rel.is_empty() && !rel.starts_with('/'), "{rel}");
                prop_assert!(rel.split('/').all(|part| !matches!(part, "" | "." | "..")), "{rel}");
            }
        }
    }
}
