//! Names and templates for what the Files pane makes, as today's
//! `app/src/panes/files.rs` has them: what the New items make, why a typed
//! name can't be used, and Duplicate's names.

use std::collections::HashSet;

use sandhill_proto::KernelspecInfo;

/// What the files pane's New items make.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewKind {
    File,
    Folder,
    Quarto,
    RScript,
    PythonScript,
    Notebook,
}

impl NewKind {
    pub const ALL: [NewKind; 6] = [
        NewKind::File,
        NewKind::Folder,
        NewKind::Quarto,
        NewKind::RScript,
        NewKind::PythonScript,
        NewKind::Notebook,
    ];

    pub fn label(self) -> &'static str {
        match self {
            NewKind::File => "New file",
            NewKind::Folder => "New folder",
            NewKind::Quarto => "New Quarto document",
            NewKind::RScript => "New R script",
            NewKind::PythonScript => "New Python script",
            NewKind::Notebook => "New notebook",
        }
    }

    /// The name the field starts with.
    pub fn start_name(self) -> &'static str {
        match self {
            NewKind::File | NewKind::Folder => "",
            NewKind::Quarto => "untitled.qmd",
            NewKind::RScript => "untitled.R",
            NewKind::PythonScript => "untitled.py",
            NewKind::Notebook => "untitled.ipynb",
        }
    }

    pub fn keys(self) -> &'static str {
        match self {
            NewKind::File => "⌘N",
            NewKind::Folder => "⌥⌘N",
            _ => "",
        }
    }
}

pub fn base_name(path: &str) -> &str {
    let path = path.trim_end_matches('/');
    path.rsplit_once('/').map_or(path, |(_, name)| name)
}

pub fn parent_of(path: &str) -> String {
    match path.trim_end_matches('/').rsplit_once('/') {
        Some(("", _)) | None => "/".into(),
        Some((dir, _)) => dir.into(),
    }
}

pub fn join_path(dir: &str, name: &str) -> String {
    format!("{}/{name}", dir.trim_end_matches('/'))
}

/// Whether `path` is `dir` or inside it.
pub fn within(path: &str, dir: &str) -> bool {
    path == dir || path.starts_with(&format!("{}/", dir.trim_end_matches('/')))
}

/// Why a typed name can't be used, if it can't. New items may be paths
/// (`raw/samples.csv` makes the folder too); a rename is one name.
pub fn name_problem(name: &str, path: bool) -> Option<&'static str> {
    if name.chars().any(|c| "\\:*?\"<>|".contains(c)) {
        return Some("A name can't contain \\ : * ? \" < > |");
    }
    if !path && name.contains('/') {
        return Some("A name can't contain /");
    }
    if name.starts_with('/')
        || name
            .split('/')
            .any(|p| p.is_empty() || p == "." || p == "..")
    {
        return Some("That isn't a name inside this folder");
    }
    None
}

fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(dot) if dot > 0 => (&name[..dot], &name[dot..]),
        _ => (name, ""),
    }
}

/// `name`, or "untitled 2.qmd" if that's taken, then "untitled 3.qmd".
pub fn free_name(name: &str, taken: &HashSet<String>) -> String {
    if !taken.contains(name) {
        return name.to_string();
    }
    let (stem, ext) = split_ext(name);
    (2..)
        .map(|n| format!("{stem} {n}{ext}"))
        .find(|c| !taken.contains(c))
        .unwrap_or_default()
}

/// Duplicate's name: "fig3 copy.qmd" or "data copy", then "fig3 copy 2.qmd".
pub fn copy_name(name: &str, dir: bool, taken: &HashSet<String>) -> String {
    let (stem, ext) = if dir { (name, "") } else { split_ext(name) };
    free_name(&format!("{stem} copy{ext}"), taken)
}

/// New Quarto code uses its initial kernel's language; without a known kernel,
/// leave only the title block so adding code after kernel selection is unambiguous.
/// R Markdown keeps its R chunk. Jupyter notebooks come from [`new_notebook`].
pub fn template(name: &str, language: Option<&str>) -> String {
    let (stem, ext) = split_ext(name);
    let title = stem.replace('"', "\\\"");
    match ext.to_ascii_lowercase().as_str() {
        ".qmd" => {
            let mut text = format!("---\ntitle: \"{title}\"\nformat: html\n---\n");
            if let Some(language) = language {
                let language = sandhill_daemon::cells::normalize_language(language);
                if matches!(language.as_str(), "r" | "python") {
                    text.push_str(&format!("\n```{{{language}}}\n\n```\n"));
                }
            }
            text
        }
        ".rmd" => {
            format!("---\ntitle: \"{title}\"\noutput: html_document\n---\n\n```{{r}}\n\n```\n")
        }
        ".r" => format!("# {name}\n\n"),
        ".md" => format!("# {stem}\n"),
        _ => String::new(),
    }
}

/// An empty notebook with one code cell, for a kernel if there is one.
pub fn new_notebook(spec: Option<&KernelspecInfo>) -> String {
    let mut metadata = serde_json::Map::new();
    if let Some(spec) = spec {
        metadata.insert(
            "kernelspec".into(),
            serde_json::json!({
                "name": spec.name,
                "display_name": spec.display_name,
                "language": spec.language,
            }),
        );
        metadata.insert(
            "language_info".into(),
            serde_json::json!({ "name": spec.language.to_ascii_lowercase() }),
        );
    }
    let notebook = serde_json::json!({
        "cells": [{
            "cell_type": "code",
            "execution_count": null,
            "id": "cell-1",
            "metadata": {},
            "outputs": [],
            "source": [],
        }],
        "metadata": metadata,
        "nbformat": 4,
        "nbformat_minor": 5,
    });
    format!(
        "{}\n",
        serde_json::to_string_pretty(&notebook).unwrap_or_default()
    )
}

#[cfg(test)]
mod tests {
    use super::{
        NewKind, base_name, copy_name, free_name, name_problem, new_notebook, parent_of, template,
        within,
    };
    use std::collections::HashSet;

    #[test]
    fn python_creation_reuses_naming() {
        let kind = NewKind::PythonScript;
        assert!(NewKind::ALL.contains(&kind));
        assert_eq!(kind.start_name(), "untitled.py");
        let taken = HashSet::from(["untitled.py".into()]);
        let name = free_name(kind.start_name(), &taken);
        assert_eq!(name, "untitled 2.py");
        assert_eq!(name_problem(&name, true), None);
    }

    #[test]
    fn checks_names() {
        assert_eq!(name_problem("a.csv", false), None);
        assert_eq!(name_problem("raw/a.csv", true), None);
        assert!(name_problem("raw/a.csv", false).is_some());
        assert!(name_problem("../a", true).is_some());
        assert!(name_problem("a:b", true).is_some());
        assert!(name_problem("", true).is_some());
    }

    #[test]
    fn names_copies() {
        let taken: HashSet<String> = ["fig3 copy.qmd".to_string()].into();
        assert_eq!(copy_name("fig3.qmd", false, &taken), "fig3 copy 2.qmd");
        assert_eq!(copy_name("data", true, &taken), "data copy");
        assert_eq!(copy_name(".env", false, &taken), ".env copy");
        assert_eq!(base_name("/p/a/b.R"), "b.R");
        assert_eq!(parent_of("/p/a"), "/p");
        assert_eq!(parent_of("/p"), "/");
        assert!(within("/p/a", "/p"));
        assert!(!within("/pa", "/p"));
    }

    #[test]
    fn quarto_templates_follow_the_kernel_language() {
        assert!(template("r.qmd", Some("python3")).contains("```{python}"));
        assert!(template("r.qmd", Some("R")).contains("```{r}"));
        assert!(!template("r.qmd", None).contains("```"));
        assert!(template("r.Rmd", Some("python")).contains("```{r}"));
    }

    #[test]
    fn writes_templates() {
        assert!(template("fig 3.qmd", None).starts_with("---\ntitle: \"fig 3\"\nformat: html"));
        assert_eq!(template("a.R", None), "# a.R\n\n");
        assert_eq!(template("a.csv", None), "");
        let nb: serde_json::Value = serde_json::from_str(&new_notebook(None)).unwrap();
        assert_eq!(nb["nbformat"], 4);
        assert_eq!(nb["cells"].as_array().unwrap().len(), 1);
    }
}
