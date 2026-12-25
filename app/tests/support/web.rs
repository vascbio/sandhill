//! Results that are web pages, for the tests of the Quarto page.

use std::fs;
use std::path::Path;

use sandhill_daemon::blobs::{BlobStore, reference};

/// A web page as each chunk's result (but `plain`'s), kept beside
/// `pages.qmd` as an earlier session left it: `large`'s in a file of its
/// own, which the page has to ask the daemon for.
pub fn kept(project: &Path, text: &str, large: &str) {
    let folder = project.join(".pages.qmd.out");
    fs::create_dir_all(folder.join("blobs")).unwrap();
    let chunks = sandhill_daemon::qmd::parse_chunks(text);
    let cells: serde_json::Map<String, serde_json::Value> = chunks
        .iter()
        .filter(|chunk| !chunk.cell_id.contains("plain"))
        .map(|chunk| {
            let page = format!(
                "<html><body>{}<script>1</script></body></html>",
                chunk.cell_id
            );
            let html = if chunk.cell_id == large {
                let page = format!("{page}<!--{}-->", "x".repeat(70_000));
                // Named by what it holds, as the daemon names it.
                let store = BlobStore::new(project.with_extension("blobs"));
                let hash = store.put(page.as_bytes()).unwrap();
                fs::write(folder.join("blobs").join(&hash), &page).unwrap();
                reference(&hash, &page)
            } else {
                page.into()
            };
            let cell = serde_json::json!({
                "code": chunk.code, "language": "python", "kernel": "python3",
                "run": format!("earlier-{}", chunk.cell_id),
                "started_ms": 1_764_800_000_000_i64, "finished_ms": 1_764_800_000_400_i64,
                "status": "ok", "execution_count": 3,
                "outputs": [{"output_type": "display_data", "metadata": {},
                    "data": {"text/html": html}}]
            });
            (chunk.cell_id.clone(), cell)
        })
        .collect();
    let index = serde_json::json!({
        "sandhill_outputs": 1, "document": "pages.qmd", "cells": cells
    });
    fs::write(folder.join("index.json"), index.to_string()).unwrap();
}
