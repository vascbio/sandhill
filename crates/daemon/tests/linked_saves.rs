use crate::common;

use std::fs;
use std::os::unix::fs::symlink;
use std::path::Path;

use common::daemon::TestDaemon;
use sandhill_proto::client::ClientError;
use sandhill_proto::{BLOB_KEY, CONFLICT_ERROR, Call, FileWritten, LinkedFileFormat};
use serde_json::{Value, json};

#[tokio::test]
async fn confirmation_is_bound_to_the_original_shown_for_a_text_save() {
    let tmp = common::tempdir().unwrap();
    let data = tmp.path().join("analysis/data");
    fs::create_dir_all(&data).unwrap();
    let original = tmp.path().join("TP53 original.tsv");
    let other = tmp.path().join("GAPDH.tsv");
    fs::write(&original, b"TP53\t1\n").unwrap();
    fs::write(&other, b"GAPDH\t2\n").unwrap();
    let modified = fs::metadata(&original).unwrap().modified().unwrap();
    fs::File::open(&other)
        .unwrap()
        .set_times(fs::FileTimes::new().set_modified(modified))
        .unwrap();
    let link = data.join("TP53.tsv");
    symlink(&original, &link).unwrap();
    let path = link.to_str().unwrap();
    let daemon = TestDaemon::start(&tmp.path().join("state")).await;
    let client = daemon.client().await;
    let opened = client.read_file(path).await.unwrap();

    let refused = client
        .write_file(path, "TP53\t3\n", Some(opened.mtime_ms))
        .await
        .unwrap_err();
    let ClientError::LinkedFile(refused) = refused else {
        panic!("{refused}")
    };
    assert_eq!(
        Path::new(&refused.original),
        original.canonicalize().unwrap()
    );
    assert_eq!(fs::read(&original).unwrap(), b"TP53\t1\n");
    assert_eq!(fs::read_link(&link).unwrap(), original);

    let confirm = || Call::WriteLinkedFile {
        path: path.into(),
        original: refused.original.clone(),
        text: "TP53\t3\n".into(),
        expected_mtime_ms: opened.mtime_ms,
        format: LinkedFileFormat::Text,
    };
    fs::remove_file(&link).unwrap();
    symlink(&other, &link).unwrap();
    let err = client.call::<FileWritten>(confirm()).await.unwrap_err();
    assert!(matches!(err, ClientError::Remote(msg) if msg.starts_with(CONFLICT_ERROR)));
    assert_eq!(fs::read(&original).unwrap(), b"TP53\t1\n");
    assert_eq!(fs::read(&other).unwrap(), b"GAPDH\t2\n");
    assert_eq!(fs::read_link(&link).unwrap(), other);

    fs::remove_file(&link).unwrap();
    symlink(&original, &link).unwrap();
    let written: FileWritten = client.call(confirm()).await.unwrap();
    assert_eq!(written.path, path);
    assert_eq!(fs::read_link(&link).unwrap(), original);
    assert_eq!(fs::read(&original).unwrap(), b"TP53\t3\n");
}

#[tokio::test]
async fn confirmed_notebook_save_restores_blobs_into_the_original() {
    let tmp = common::tempdir().unwrap();
    let data = tmp.path().join("analysis/data");
    fs::create_dir_all(&data).unwrap();
    let original = tmp.path().join("ACTB.ipynb");
    let link = data.join("ACTB.ipynb");
    let image = "iVBORw0KGgo=";
    let notebook = json!({
        "cells": [{"cell_type": "code", "id": "actb", "metadata": {}, "source": ["ACTB = 1"], "execution_count": 1,
            "outputs": [{"output_type": "display_data", "metadata": {}, "data": {"image/png": image}}]}],
        "metadata": {}, "nbformat": 4, "nbformat_minor": 5
    });
    fs::write(&original, notebook.to_string()).unwrap();
    symlink(&original, &link).unwrap();
    let path = link.to_str().unwrap();
    let daemon = TestDaemon::start(&tmp.path().join("state")).await;
    let client = daemon.client().await;
    let opened = client.read_notebook(path).await.unwrap();
    let mut edited: Value = serde_json::from_str(&opened.text).unwrap();
    assert!(edited["cells"][0]["outputs"][0]["data"]["image/png"][BLOB_KEY].is_string());
    edited["cells"][0]["source"] = json!(["ACTB = 2"]);
    let edit = edited.to_string();
    let refused = client
        .write_notebook(path, &edit, Some(opened.mtime_ms))
        .await
        .unwrap_err();
    let ClientError::LinkedFile(refused) = refused else {
        panic!("{refused}")
    };
    let written: FileWritten = client
        .call(Call::WriteLinkedFile {
            path: path.into(),
            original: refused.original,
            text: edit,
            expected_mtime_ms: opened.mtime_ms,
            format: LinkedFileFormat::Notebook,
        })
        .await
        .unwrap();
    assert_eq!(written.path, path);
    assert_eq!(fs::read_link(&link).unwrap(), original);
    let saved: Value = serde_json::from_slice(&fs::read(&original).unwrap()).unwrap();
    assert_eq!(saved["cells"][0]["source"], json!(["ACTB = 2"]));
    assert_eq!(saved["cells"][0]["outputs"][0]["data"]["image/png"], image);
}
